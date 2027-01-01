pub mod account;
pub mod attach_target;
pub mod bank_statement;
pub mod barter;
pub mod board_price;
#[cfg(test)]
mod broker_bill_month_tests;
pub mod broker_debit;
#[cfg(test)]
mod broker_debit_tests;
pub mod broker_debits;
#[cfg(test)]
pub(crate) mod broker_load_back_tests;
#[cfg(test)]
mod broker_payment_undone_tests;
pub mod brokerage;
pub mod card;
pub mod card_label;
pub mod cash_forecast;
pub mod category;
pub mod commercial;
pub mod commission;
pub mod company;
pub mod company_withdrawal;
pub mod contract;
pub mod contract_advance;
pub mod contract_attachment;
pub mod contract_link;
pub mod contracts_totals;
pub mod document;
pub mod employee_payment;
pub mod encontro;
pub mod encontro_list;
pub mod expense_report;
pub mod fixation;
#[cfg(test)]
pub(crate) mod fixtures;
pub mod forget_encontro_reasons;
pub mod freight;
pub mod harvest_closing;
pub mod harvest_position;
pub mod input_purchase;
pub mod intercompany;
pub mod movement;
pub mod not_charged;
pub mod paid_by_other;
pub mod partner_contract;
pub mod partner_credit;
pub mod payment_load;
pub mod period_close;
pub mod period_lock;
#[cfg(test)]
mod period_lock_tests;
pub mod producer_withholding;
pub mod purchase;
pub mod purchase_request_expense;
#[cfg(test)]
mod purchase_request_expense_tests;
pub mod purchase_withholding;
pub mod quality_standard;
pub mod receiving_capacity;
pub mod refund_proof;
#[cfg(test)]
mod release_due_tests;
pub mod reversal;
#[cfg(test)]
mod reversal_tests;
pub mod sale;
pub mod service_contract;
pub mod service_statement;
pub mod settings;
pub mod settlement;
pub mod shareholder;
pub mod sharing;
pub mod shortfall_charge;
pub mod staged_upload;
pub mod title;
#[cfg(test)]
mod title_reversal_tests;
pub mod transaction;
pub mod undo_check;
#[cfg(test)]
pub(crate) mod undone_bill_tests;
pub(crate) mod unsaved_files;
pub mod withdrawal;
pub mod withholding;
pub mod withholding_competence;
pub mod withholding_tax;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::ActionPerformed;
pub use shared_kernel::idempotency::record_removed;
use shared_kernel::idempotency::{Attempt, RequestKey};
use shared_kernel::{Actor, CallerKind, DomainError, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::ports::harvest_catalog::HarvestCatalog;
use crate::application::ports::member_directory::MemberDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::ports::planting_directory::{PlantingDirectory, PlantingInfo};
use crate::application::ports::product_catalog::{ProductCatalog, ProductInfo};
use crate::application::ports::purchase_request_directory::PurchaseRequestDirectory;
use crate::application::ports::stock_directory::StockDirectory;
use crate::application::ports::ticket_directory::TicketDirectory;
use crate::application::repositories::traits::account_repository::AccountRepository;
use crate::application::repositories::traits::board_price_repository::BoardPriceRepository;
use crate::application::repositories::traits::brokerage_repository::BrokerageRepository;
use crate::application::repositories::traits::card_repository::{CardLabel, CardRepository};
use crate::application::repositories::traits::category_repository::CategoryRepository;
use crate::application::repositories::traits::commission_repository::CommissionRepository;
use crate::application::repositories::traits::company_withdrawal_repository::CompanyWithdrawalRepository;
use crate::application::repositories::traits::contract_attachment_repository::ContractAttachmentRepository;
use crate::application::repositories::traits::contract_link_repository::ContractLinkRepository;
use crate::application::repositories::traits::contract_repository::{
    ContractRepository, ContractTotals,
};
use crate::application::repositories::traits::credit_card_repository::{
    CreditCardRepository, SettlementBill,
};
use crate::application::repositories::traits::document_repository::DocumentRepository;
use crate::application::repositories::traits::employee_payment_repository::EmployeePaymentRepository;
use crate::application::repositories::traits::expense_report_repository::ExpenseReportRepository;
use crate::application::repositories::traits::fiscal_note_title_repository::FiscalNoteTitleRepository;
use crate::application::repositories::traits::fixation_repository::FixationRepository;
use crate::application::repositories::traits::freight_repository::FreightRepository;
use crate::application::repositories::traits::harvest_closing_repository::HarvestClosingRepository;
use crate::application::repositories::traits::input_purchase_repository::InputPurchaseRepository;
use crate::application::repositories::traits::monthly_withholding_repository::MonthlyWithholdingRepository;
use crate::application::repositories::traits::paid_by_other_repository::{
    OffsetLabel, PaidByOtherRepository,
};
use crate::application::repositories::traits::partner_contract_attachment_repository::PartnerContractAttachmentRepository;
use crate::application::repositories::traits::partner_contract_repository::PartnerContractRepository;
use crate::application::repositories::traits::purchase_repository::PurchaseRepository;
use crate::application::repositories::traits::purchase_withholding_repository::{
    Guide, GuideFilter, PurchaseWithholdingRepository,
};
use crate::application::repositories::traits::quality_standard_repository::QualityStandardRepository;
use crate::application::repositories::traits::sale_repository::SaleRepository;
use crate::application::repositories::traits::service_contract_repository::ServiceContractRepository;
use crate::application::repositories::traits::settings_repository::SettingsRepository;
use crate::application::repositories::traits::settlement_repository::{
    NotChargedOfTitles, SettlementRepository,
};
use crate::application::repositories::traits::shareholder_repository::ShareholderRepository;
use crate::application::repositories::traits::sharing_repository::{
    BothSidesLabel, PaymentView, SharingRepository,
};
use crate::application::repositories::traits::title_repository::TitleRepository;
use crate::application::repositories::traits::transaction_repository::TransactionRepository;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored, UnitOfWork};
use crate::application::repositories::traits::withdrawal_repository::WithdrawalRepository;
use crate::application::repositories::traits::withholding_tax_repository::WithholdingTaxRepository;
use crate::application::repositories::traits::write_idempotency_repository::WriteIdempotencyRepository;
use crate::application::usecases::category::category_json;
use crate::enterprise::entities::board_price::BoardPrice;
use crate::enterprise::entities::category::Category;
use crate::enterprise::entities::commission::Commission;
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::fixation::Fixation;
use crate::enterprise::entities::offset::Offset;
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::card_kind::CardKind;
use crate::enterprise::value_objects::commission_origin::CommissionOrigin;
use crate::enterprise::value_objects::offset_purpose::OffsetPurpose;
use crate::enterprise::value_objects::system_category::SystemCategory;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

#[derive(Clone)]
pub struct Repositories {
    pub accounts: Arc<dyn AccountRepository>,
    pub cards: Arc<dyn CardRepository>,
    pub credit_cards: Arc<dyn CreditCardRepository>,
    pub paid_by_other: Arc<dyn PaidByOtherRepository>,
    pub transactions: Arc<dyn TransactionRepository>,
    pub categories: Arc<dyn CategoryRepository>,
    pub titles: Arc<dyn TitleRepository>,
    pub settlements: Arc<dyn SettlementRepository>,
    pub board_prices: Arc<dyn BoardPriceRepository>,
    pub settings: Arc<dyn SettingsRepository>,
    pub contracts: Arc<dyn ContractRepository>,
    pub contract_attachments: Arc<dyn ContractAttachmentRepository>,
    pub partner_contract_attachments: Arc<dyn PartnerContractAttachmentRepository>,
    pub fixations: Arc<dyn FixationRepository>,
    pub links: Arc<dyn ContractLinkRepository>,
    pub purchases: Arc<dyn PurchaseRepository>,
    pub fiscal_note_titles: Arc<dyn FiscalNoteTitleRepository>,
    pub sales: Arc<dyn SaleRepository>,
    pub company_withdrawals: Arc<dyn CompanyWithdrawalRepository>,
    pub withdrawals: Arc<dyn WithdrawalRepository>,
    pub input_purchases: Arc<dyn InputPurchaseRepository>,
    pub employee_payments: Arc<dyn EmployeePaymentRepository>,
    pub freights: Arc<dyn FreightRepository>,
    pub withholding_taxes: Arc<dyn WithholdingTaxRepository>,
    pub monthly_withholdings: Arc<dyn MonthlyWithholdingRepository>,
    pub purchase_withholdings: Arc<dyn PurchaseWithholdingRepository>,
    pub brokerages: Arc<dyn BrokerageRepository>,
    pub commissions: Arc<dyn CommissionRepository>,
    pub quality_standards: Arc<dyn QualityStandardRepository>,
    pub harvest_closings: Arc<dyn HarvestClosingRepository>,
    pub partner_contracts: Arc<dyn PartnerContractRepository>,
    pub service_contracts: Arc<dyn ServiceContractRepository>,
    pub service_contract_attachments: Arc<dyn ContractAttachmentRepository>,
    pub documents: Arc<dyn DocumentRepository>,
    pub expense_report: Arc<dyn ExpenseReportRepository>,
    pub sharing: Arc<dyn SharingRepository>,
    pub shareholders: Arc<dyn ShareholderRepository>,
    pub competence:
        Arc<dyn crate::application::repositories::traits::competence_reader::CompetenceReader>,
    pub write_idempotency: Arc<dyn WriteIdempotencyRepository>,
    pub unit_of_work: Arc<dyn UnitOfWork>,
}

#[derive(Clone)]
pub struct Ports {
    pub partners: Arc<dyn PartnerDirectory>,
    pub products: Arc<dyn ProductCatalog>,
    pub harvests: Arc<dyn HarvestCatalog>,
    pub tickets: Arc<dyn TicketDirectory>,
    pub stock: Arc<dyn StockDirectory>,
    pub members: Arc<dyn MemberDirectory>,
    pub plantings: Arc<dyn PlantingDirectory>,
    pub purchase_requests: Arc<dyn PurchaseRequestDirectory>,
}

pub fn rule(code: &'static str, message: &str) -> UseCaseError {
    UseCaseError::Domain(DomainError::Rule {
        code,
        message: message.to_string(),
    })
}

/// The user with the permission who acts on screen, never an integration key nor the assistant.
pub fn require_on_screen(
    actor: &Actor,
    permission: &'static str,
    message: &str,
) -> Result<Uuid, UseCaseError> {
    actor.require(permission)?;
    let user_id = actor.caller().require_user()?;
    if actor.caller().assistant_connection_id().is_some() {
        return Err(UseCaseError::ForbiddenBecause {
            permission,
            message: message.to_string(),
        });
    }
    Ok(user_id)
}

/// `Actor::hides_pay` (#158). In the tests, `fixtures::WITHOUT_PAY` answers too: until
/// `effective_codes` opens the bills without the pay, no permission gives such an actor.
#[cfg(not(test))]
pub(crate) fn hides_pay(actor: &Actor) -> bool {
    actor.hides_pay()
}
#[cfg(test)]
pub(crate) use fixtures::hides_pay;

/// Each person's pay doesn't exist for who may not see it (#158): the record `id`, an `entity`, is
/// not found. Asked right after the permission, before any answer that would tell it exists: its
/// version, or what an earlier `Idempotency-Key` saved.
pub async fn refuse_hidden_pay(
    repositories: &Repositories,
    actor: &Actor,
    id: Uuid,
    entity: &'static str,
) -> Result<(), UseCaseError> {
    if hidden_pay(repositories.titles.as_ref(), actor, &[id])
        .await?
        .is_empty()
    {
        return Ok(());
    }
    Err(UseCaseError::NotFound(entity))
}

/// Of these records, the ones that show a person's pay, when this caller may not see it (#158).
/// None to everyone else.
pub async fn hidden_pay(
    titles: &dyn TitleRepository,
    actor: &Actor,
    ids: &[Uuid],
) -> Result<HashSet<Uuid>, UseCaseError> {
    if ids.is_empty() || !hides_pay(actor) {
        return Ok(HashSet::new());
    }
    Ok(titles.payroll_among(actor.company_id(), ids).await?)
}

/// The category a request names. A payroll one doesn't exist for who doesn't see each person's pay
/// (#158).
pub async fn named_category(
    repositories: &Repositories,
    actor: &Actor,
    id: Uuid,
) -> Result<Category, UseCaseError> {
    repositories
        .categories
        .find(actor.company_id(), id)
        .await?
        .filter(|category| !category.is_payroll() || !hides_pay(actor))
        .ok_or(UseCaseError::NotFound("category"))
}

/// The attempt of a request that came with an `Idempotency-Key`. Call it after the permission
/// checks.
pub fn attempt_of(
    actor: &Actor,
    retry: Option<&RequestKey>,
) -> Result<Option<Attempt>, UseCaseError> {
    retry
        .map(|retry| Attempt::new(actor, retry.clone()))
        .transpose()
}

/// Whether a typed reason is shown to the caller: only to who could already read it in the audit, a
/// user with `change_record:read`, not through the assistant.
pub fn reads_reasons(actor: &Actor) -> bool {
    actor.has("change_record:read")
        && actor.user_id().is_some()
        && actor.caller().assistant_connection_id().is_none()
}

pub fn conflict(code: &'static str, message: &str) -> UseCaseError {
    UseCaseError::Conflict {
        code,
        message: message.to_string(),
    }
}

pub fn invalid(field: &'static str, message: &str) -> UseCaseError {
    UseCaseError::Domain(DomainError::Invalid {
        field,
        message: message.to_string(),
    })
}

pub fn brl(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    format!("{sign}R$ {}", hundredths(cents.unsigned_abs()))
}

/// `130000` as `1.300,00`.
pub fn hundredths(value: u64) -> String {
    let digits = (value / 100).to_string();
    let mut whole = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            whole.push('.');
        }
        whole.push(digit);
    }
    format!("{whole},{:02}", value % 100)
}

pub fn require_system(actor: &Actor) -> Result<(), UseCaseError> {
    match actor.caller().kind() {
        CallerKind::System => Ok(()),
        _ => Err(UseCaseError::Forbidden("system")),
    }
}

pub fn page(page: Option<u32>, per_page: Option<u32>) -> Result<PageRequest, UseCaseError> {
    Ok(PageRequest::new(page, per_page)?)
}

pub fn parse<T: std::str::FromStr<Err = DomainError>>(
    value: Option<&str>,
) -> Result<Option<T>, UseCaseError> {
    Ok(value
        .filter(|value| !value.is_empty())
        .map(str::parse)
        .transpose()?)
}

pub async fn require_partners(
    ports: &Ports,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<(), UseCaseError> {
    if ids.is_empty() {
        return Ok(());
    }
    let found = ports.partners.names(company_id, ids).await?;
    if ids.iter().all(|id| found.contains_key(id)) {
        Ok(())
    } else {
        Err(UseCaseError::NotFound("partner"))
    }
}

pub async fn require_partner(
    ports: &Ports,
    company_id: Uuid,
    partner_id: Uuid,
) -> Result<(), UseCaseError> {
    if ports.partners.exists(company_id, partner_id).await? {
        Ok(())
    } else {
        Err(UseCaseError::NotFound("partner"))
    }
}

pub async fn require_planting(
    plantings: &dyn PlantingDirectory,
    company_id: Uuid,
    planting_id: Option<Uuid>,
) -> Result<(), UseCaseError> {
    let Some(planting_id) = planting_id else {
        return Ok(());
    };
    let found = plantings
        .find(company_id, &[planting_id])
        .await?
        .into_iter()
        .any(|planting| planting.id == planting_id && !planting.removed);
    if found {
        Ok(())
    } else {
        Err(UseCaseError::NotFound("planting"))
    }
}

pub async fn require_machine(
    plantings: &dyn PlantingDirectory,
    company_id: Uuid,
    machine_id: Option<Uuid>,
) -> Result<(), UseCaseError> {
    let Some(machine_id) = machine_id else {
        return Ok(());
    };
    let machine = plantings
        .machines(company_id, &[machine_id])
        .await?
        .into_iter()
        .find(|machine| machine.id == machine_id)
        .ok_or(UseCaseError::NotFound("machine"))?;
    if machine.active {
        Ok(())
    } else {
        Err(invalid(
            "machine_id",
            "Esta máquina está desativada. Escolha outra.",
        ))
    }
}

pub async fn find_product(
    ports: &Ports,
    company_id: Uuid,
    product_id: Uuid,
) -> Result<ProductInfo, UseCaseError> {
    ports
        .products
        .find(company_id, &[product_id])
        .await?
        .into_iter()
        .find(|product| product.id == product_id)
        .ok_or(UseCaseError::NotFound("product"))
}

pub async fn product_name(
    ports: &Ports,
    company_id: Uuid,
    product_id: Uuid,
) -> Result<Option<String>, UseCaseError> {
    Ok(ports
        .products
        .find(company_id, &[product_id])
        .await?
        .into_iter()
        .find(|product| product.id == product_id)
        .map(|product| product.name))
}

pub async fn system_category(
    repositories: &Repositories,
    actor: &Actor,
    key: SystemCategory,
) -> Result<Category, UseCaseError> {
    if let Some(category) = repositories
        .categories
        .system(actor.company_id(), key)
        .await?
    {
        return Ok(category);
    }
    ensure_categories(repositories, actor).await?;
    repositories
        .categories
        .system(actor.company_id(), key)
        .await?
        .ok_or(UseCaseError::NotFound("category"))
}

/// ADR 0025 D4.5: the system category `key` of `company_id`, which may be another company than
/// the actor's (A's receivable category from B's request), created in its own small commit when
/// missing and audited there as `finance.category.register_system`.
pub async fn system_category_of(
    repositories: &Repositories,
    actor: &Actor,
    company_id: Uuid,
    key: SystemCategory,
) -> Result<Category, UseCaseError> {
    if let Some(category) = repositories.categories.system(company_id, key).await? {
        return Ok(category);
    }
    let category = Category::system(company_id, key);
    let mut action = ActionPerformed::new(
        actor,
        "finance.category.register_system",
        "category",
        category.id(),
    )
    .after(category_json(&category));
    action.company_id = Some(company_id);
    Ok(repositories
        .categories
        .ensure_system(&category, &action)
        .await?)
}

pub async fn ensure_categories(
    repositories: &Repositories,
    actor: &Actor,
) -> Result<(), UseCaseError> {
    let defaults = Category::defaults(actor.company_id())?;
    let action = ActionPerformed::new(
        actor,
        "finance.category.register_defaults",
        "company",
        actor.company_id(),
    )
    .after(json!({
        "categories": defaults
            .iter()
            .map(|category| json!({
                "id": category.id(),
                "name": category.name(),
                "kind": category.kind().as_str(),
                "system_key": category.system_key().map(|key| key.as_str()),
            }))
            .collect::<Vec<_>>(),
    }));
    repositories
        .categories
        .ensure_defaults(actor.company_id(), &defaults, &action)
        .await?;
    add_missing_system_categories(repositories, actor).await
}

async fn add_missing_system_categories(
    repositories: &Repositories,
    actor: &Actor,
) -> Result<(), UseCaseError> {
    let present = repositories
        .categories
        .system_keys(actor.company_id())
        .await?;
    let mut changes = Changes::default();
    for key in SystemCategory::EVERY {
        if present.contains(&key) {
            continue;
        }
        let existing = repositories
            .categories
            .by_name(actor.company_id(), key.name())
            .await?;
        match existing {
            Some(stored) if stored.can_become(key) => {
                let mut category = stored.clone();
                category.become_system(key);
                let action = ActionPerformed::new(
                    actor,
                    "finance.category.register_system",
                    "category",
                    category.id(),
                )
                .before(category_json(&stored))
                .after(category_json(&category))
                .personal_fields(["/name"]);
                changes.categories.push(Stored::Changed(category));
                changes.actions.push(action);
            }
            existing => {
                let category = match existing {
                    Some(_) => Category::system_beside(actor.company_id(), key),
                    None => Category::system(actor.company_id(), key),
                };
                let action = ActionPerformed::new(
                    actor,
                    "finance.category.register_system",
                    "category",
                    category.id(),
                )
                .after(category_json(&category));
                repositories
                    .categories
                    .ensure_system(&category, &action)
                    .await?;
            }
        }
    }
    if !changes.categories.is_empty() {
        repositories.unit_of_work.commit(changes).await?;
    }
    Ok(())
}

#[derive(Debug, Clone, Default)]
pub struct Labels {
    partners: HashMap<Uuid, String>,
    products: HashMap<Uuid, ProductInfo>,
    removed_products: HashSet<Uuid>,
    harvests: HashMap<Uuid, String>,
    accounts: HashMap<Uuid, String>,
    transaction_cards: HashMap<Uuid, CardLabel>,
    settlement_cards: HashMap<Uuid, CardLabel>,
    settlement_bills: HashMap<Uuid, Vec<SettlementBill>>,
    both_sides: HashMap<Uuid, BothSidesLabel>,
    categories: HashMap<Uuid, Category>,
    tickets: HashMap<Uuid, String>,
    contracts: HashMap<Uuid, Contract>,
    contract_totals: HashMap<Uuid, ContractTotals>,
    fixations: HashMap<Uuid, Fixation>,
    board_prices: HashMap<Uuid, BoardPrice>,
    titles: HashMap<Uuid, Title>,
    origin_statuses: HashMap<Uuid, String>,
    allocation_sales: HashMap<Uuid, Uuid>,
    commissions: HashMap<Uuid, Commission>,
    plantings: HashMap<Uuid, PlantingInfo>,
    machines: HashMap<Uuid, String>,
    purchase_requests: HashMap<Uuid, String>,
    offsets: HashMap<Uuid, Offset>,
    offset_labels: HashMap<Uuid, OffsetLabel>,
    intercompany: HashMap<Uuid, PaymentView>,
    refund_payments: HashMap<Uuid, (Uuid, String)>,
    refunds_by_transaction: HashMap<Uuid, Uuid>,
    members: HashMap<Uuid, String>,
    documents: HashMap<Uuid, String>,
    partner_contracts: HashMap<Uuid, String>,
    service_contracts: HashMap<Uuid, String>,
    open_pairs: Option<std::collections::HashSet<(Uuid, Uuid)>>,
    not_charged: HashMap<Uuid, Vec<NotChargedOfTitles>>,
    not_charged_shares: HashMap<(Uuid, i16), i64>,
    reversed_shares: HashMap<(Uuid, i16), i64>,
    encontro_shares: HashMap<(Uuid, i16), i64>,
    advance_shares: HashMap<(Uuid, i16), i64>,
    advance_balances: HashMap<Uuid, i64>,
    reads_title_money: bool,
    guides: HashMap<Uuid, Guide>,
    undone_bills: HashSet<Uuid>,
}

fn share_of(shares: &HashMap<(Uuid, i16), i64>, title_id: Uuid, number: Option<i16>) -> i64 {
    shares
        .iter()
        .filter(|((title, installment), _)| {
            *title == title_id && number.is_none_or(|number| *installment == number)
        })
        .map(|(_, amount)| amount)
        .sum()
}

impl Labels {
    /// Where a settlement paid with a credit card fell, by installment.
    pub fn settlement_bills(&self, id: Uuid) -> &[SettlementBill] {
        self.settlement_bills.get(&id).map_or(&[], Vec::as_slice)
    }

    /// #140 A2.6: the title's "Não cobrar" offsets, live and reversed, each with only its
    /// settlements on this title.
    pub fn not_charged_of(&self, title_id: Uuid) -> &[NotChargedOfTitles] {
        self.not_charged.get(&title_id).map_or(&[], Vec::as_slice)
    }

    /// The live "Não cobrar" share of the title's installment (or of the whole title with
    /// `None`); amounts only, loaded for every title the labels carry.
    pub fn not_charged_share(&self, title_id: Uuid, number: Option<i16>) -> i64 {
        share_of(&self.not_charged_shares, title_id, number)
    }

    /// What a reversal took from the title's installment (or from the whole title with `None`);
    /// loaded with [`not_charged_share`](Self::not_charged_share) and never part of it.
    pub fn reversed_share(&self, title_id: Uuid, number: Option<i16>) -> i64 {
        share_of(&self.reversed_shares, title_id, number)
    }

    /// Whether the title's operation was undone after a payment: what is left of it nobody owes.
    pub fn is_undone_bill(&self, title_id: Uuid) -> bool {
        self.undone_bills.contains(&title_id)
    }

    /// The title as a month's withheld-tax payable (guia).
    pub fn guide(&self, title_id: Uuid) -> Option<&Guide> {
        self.guides.get(&title_id)
    }

    /// What a live encontro settled of the title's installment (or of the whole title with `None`).
    pub fn encontro_share(&self, title_id: Uuid, number: Option<i16>) -> i64 {
        share_of(&self.encontro_shares, title_id, number)
    }

    /// What a contract's advance settled of the title; 0 when the read did not ask for it.
    pub fn advance_share(&self, title_id: Uuid) -> i64 {
        share_of(&self.advance_shares, title_id, None)
    }

    /// What can be deducted now from the bill of a load of the contract; `None` when nothing can,
    /// or the read did not ask for it.
    pub fn advance_available(&self, title: &Title, contract_id: Uuid) -> Option<i64> {
        let balance = *self.advance_balances.get(&contract_id)?;
        (balance > 0 && contract_advance::takes_deduction(title))
            .then(|| balance.min(title.open_amount()))
    }

    /// Whether the caller sees how much of each load's bill was settled.
    pub fn reads_title_money(&self) -> bool {
        self.reads_title_money
    }

    /// Whether the producer is the seller of an open contract of the product; `None` when the
    /// read did not ask for it.
    pub fn has_open_partner_contract(&self, producer_id: Uuid, product_id: Uuid) -> Option<bool> {
        self.open_pairs
            .as_ref()
            .map(|pairs| pairs.contains(&(producer_id, product_id)))
    }

    pub fn partner_contract_number(&self, id: Uuid) -> Option<&str> {
        self.partner_contracts.get(&id).map(String::as_str)
    }

    pub fn document(&self, id: Uuid) -> Option<&str> {
        self.documents.get(&id).map(String::as_str)
    }

    pub fn partner(&self, id: Uuid) -> Option<&str> {
        self.partners.get(&id).map(String::as_str)
    }

    pub fn product(&self, id: Uuid) -> Option<&ProductInfo> {
        self.products.get(&id)
    }

    /// Removed, or deleted for good: it has no page any more. Only for `recorded_products`.
    pub fn product_removed(&self, id: Uuid) -> bool {
        self.removed_products.contains(&id) || !self.products.contains_key(&id)
    }

    pub fn harvest(&self, id: Uuid) -> Option<&str> {
        self.harvests.get(&id).map(String::as_str)
    }

    pub fn account(&self, id: Uuid) -> Option<&str> {
        self.accounts.get(&id).map(String::as_str)
    }

    /// The card a transaction was paid with (ADR 0053 D3).
    pub fn transaction_card(&self, transaction_id: Uuid) -> Option<&CardLabel> {
        self.transaction_cards.get(&transaction_id)
    }

    pub fn settlement_card(&self, settlement_id: Uuid) -> Option<&CardLabel> {
        self.settlement_cards.get(&settlement_id)
    }

    /// The payment in two companies this settlement is one side of, while it is live in both.
    pub fn both_sides(&self, settlement_id: Uuid) -> Option<&BothSidesLabel> {
        self.both_sides.get(&settlement_id)
    }

    pub fn set_settlement_card(&mut self, settlement_id: Uuid, card: Option<CardLabel>) {
        match card {
            Some(card) => self.settlement_cards.insert(settlement_id, card),
            None => self.settlement_cards.remove(&settlement_id),
        };
    }

    pub fn category(&self, id: Uuid) -> Option<&Category> {
        self.categories.get(&id)
    }

    pub fn ticket(&self, id: Uuid) -> Option<&str> {
        self.tickets.get(&id).map(String::as_str)
    }

    pub fn contract(&self, id: Uuid) -> Option<&Contract> {
        self.contracts.get(&id)
    }

    pub fn contract_over_delivered(&self, id: Uuid) -> Option<bool> {
        let contract = self.contracts.get(&id)?;
        let totals = self.contract_totals.get(&id)?;
        Some(
            contract
                .progress(totals.delivered, totals.delivered_value)
                .is_gt(),
        )
    }

    pub fn fixation(&self, id: Uuid) -> Option<&Fixation> {
        self.fixations.get(&id)
    }

    pub fn board_price(&self, id: Uuid) -> Option<&BoardPrice> {
        self.board_prices.get(&id)
    }

    pub fn service_contract_number(&self, id: Uuid) -> Option<&str> {
        self.service_contracts.get(&id).map(String::as_str)
    }

    pub fn title_of(&self, origin_id: Uuid) -> Option<&Title> {
        self.titles.get(&origin_id)
    }

    pub fn origin_status(&self, origin_id: Uuid) -> Option<&str> {
        self.origin_statuses.get(&origin_id).map(String::as_str)
    }

    pub fn sale_of_allocation(&self, allocation_id: Uuid) -> Option<Uuid> {
        self.allocation_sales.get(&allocation_id).copied()
    }

    pub fn planting(&self, id: Uuid) -> Option<String> {
        let planting = self.plantings.get(&id)?;
        let harvest = self.harvest(planting.harvest_id)?;
        Some(format!("{} · {harvest}", planting.field_name))
    }

    pub fn machine(&self, id: Uuid) -> Option<&str> {
        self.machines.get(&id).map(String::as_str)
    }

    pub fn purchase_request_number(&self, id: Uuid) -> Option<&str> {
        self.purchase_requests.get(&id).map(String::as_str)
    }

    pub fn commission_of(&self, delivery_id: Uuid) -> Option<&Commission> {
        self.commissions.get(&delivery_id)
    }

    /// An inter-company payment in the active company's view (ADR 0025 AC-11 labels).
    /// The other company of an inter-company title, as its name was at the payment.
    pub fn title_company(&self, origin: TitleOrigin) -> Option<&str> {
        origin
            .intercompany_payment_id()
            .and_then(|id| self.intercompany(id))
            .map(|view| view.other_company_name.as_str())
            .or_else(|| {
                let id = origin.intercompany_refund_id()?;
                self.refund_payments.get(&id).map(|(_, name)| name.as_str())
            })
    }

    /// The payment behind an inter-company title, a refund's included.
    pub fn title_payment(&self, origin: TitleOrigin) -> Option<Uuid> {
        origin.intercompany_payment_id().or_else(|| {
            let id = origin.intercompany_refund_id()?;
            self.refund_payments.get(&id).map(|(payment, _)| *payment)
        })
    }

    /// The live refund that entered the company's credit card by this transaction.
    pub fn intercompany_refund(&self, transaction_id: Uuid) -> Option<Uuid> {
        self.refunds_by_transaction.get(&transaction_id).copied()
    }

    pub fn intercompany(&self, payment_id: Uuid) -> Option<&PaymentView> {
        self.intercompany.get(&payment_id)
    }

    pub fn offset(&self, id: Uuid) -> Option<&Offset> {
        self.offsets.get(&id)
    }

    /// Whose card an offset was paid with (ADR 0053 D9).
    pub fn offset_label(&self, offset_id: Uuid) -> Option<&OffsetLabel> {
        self.offset_labels.get(&offset_id)
    }

    pub fn member(&self, id: Uuid) -> Option<&str> {
        self.members.get(&id).map(String::as_str)
    }
}

#[derive(Debug, Clone, Default)]
pub struct LabelIds {
    pub partners: Vec<Uuid>,
    pub products: Vec<Uuid>,
    /// Products to show even when removed since.
    pub recorded_products: Vec<Uuid>,
    pub harvests: Vec<Uuid>,
    pub accounts: Vec<Uuid>,
    /// The transactions, and the settlements, whose card is wanted.
    pub transaction_cards: Vec<Uuid>,
    pub settlement_cards: Vec<Uuid>,
    pub categories: Vec<Uuid>,
    pub tickets: Vec<Uuid>,
    pub contracts: Vec<Uuid>,
    pub contract_deliveries: Vec<Uuid>,
    pub fixations: Vec<Uuid>,
    pub board_prices: Vec<Uuid>,
    pub titles: Vec<TitleOrigin>,
    pub origin_statuses: Vec<TitleOrigin>,
    pub allocation_sales: Vec<Uuid>,
    pub commissions: Vec<CommissionOrigin>,
    pub plantings: Vec<Uuid>,
    pub machines: Vec<Uuid>,
    pub purchase_requests: Vec<Uuid>,
    pub offsets: Vec<Uuid>,
    pub intercompany_payments: Vec<Uuid>,
    pub intercompany_refunds: Vec<Uuid>,
    pub members: Vec<Uuid>,
    pub documents: Vec<Uuid>,
    pub partner_contracts: Vec<Uuid>,
    pub service_contracts: Vec<Uuid>,
    /// The titles whose "Não cobrar" history (reasons and authors) is wanted (#140 A2.6): only
    /// for a caller who reads the title.
    pub not_charged_titles: Vec<Uuid>,
    /// The titles whose live "Não cobrar" amounts are wanted (no reason, no author).
    pub not_charged_amounts: Vec<Uuid>,
    /// The titles that are a month's withheld-tax payable (guia).
    pub guides: Vec<Uuid>,
    /// (producer, product) of the withdrawals whose `partner_contract_linkable` is wanted;
    /// `None` when it is not asked.
    pub linkable_pairs: Option<Vec<(Uuid, Uuid)>>,
    /// The contracts whose balance in advance is wanted.
    pub advance_balances: Vec<Uuid>,
    /// Whether the caller reads the titles of the loads.
    pub title_money: bool,
    /// Whether the caller sees what a contract's advance settled of the titles.
    pub advance_shares: bool,
}

fn unique(mut ids: Vec<Uuid>) -> Vec<Uuid> {
    ids.sort();
    ids.dedup();
    ids
}

pub async fn load_labels(
    repositories: &Repositories,
    ports: &Ports,
    company_id: Uuid,
    ids: LabelIds,
) -> Result<Labels, UseCaseError> {
    let mut labels = Labels {
        reads_title_money: ids.title_money,
        ..Labels::default()
    };
    let mut partners = ids.partners;
    let mut products = ids.products;
    let mut harvests = ids.harvests;
    let mut fixations = ids.fixations;
    let mut titles = ids.titles;

    let contract_ids = unique(ids.contracts);
    if !contract_ids.is_empty() {
        for contract in repositories
            .contracts
            .find_many(company_id, &contract_ids)
            .await?
        {
            partners.push(contract.partner_id());
            products.push(contract.product_id());
            harvests.push(contract.harvest_id());
            labels.contracts.insert(contract.id(), contract);
        }
    }
    let advanced_ids = unique(ids.advance_balances);
    if !advanced_ids.is_empty() {
        for line in repositories
            .contracts
            .advances(company_id, &advanced_ids)
            .await?
        {
            *labels
                .advance_balances
                .entry(line.advance.contract_id)
                .or_default() += line.balance();
        }
    }
    let delivery_ids = unique(ids.contract_deliveries);
    if !delivery_ids.is_empty() {
        labels.contract_totals = repositories
            .contracts
            .totals(company_id, &delivery_ids)
            .await?;
    }
    let partner_contract_ids = unique(ids.partner_contracts);
    if !partner_contract_ids.is_empty() {
        labels.partner_contracts = repositories
            .partner_contracts
            .numbers(company_id, &partner_contract_ids)
            .await?;
    }
    let service_contract_ids = unique(ids.service_contracts);
    if !service_contract_ids.is_empty() {
        labels.service_contracts = repositories
            .service_contracts
            .numbers(company_id, &service_contract_ids)
            .await?;
    }
    if let Some(mut pairs) = ids.linkable_pairs {
        pairs.sort();
        pairs.dedup();
        labels.open_pairs = Some(
            repositories
                .partner_contracts
                .open_pairs(company_id, &pairs)
                .await?,
        );
    }
    let fixation_ids = unique(std::mem::take(&mut fixations));
    if !fixation_ids.is_empty() {
        for fixation in repositories
            .fixations
            .find_many(company_id, &fixation_ids)
            .await?
        {
            titles.push(TitleOrigin::Fixation(fixation.id()));
            labels.fixations.insert(fixation.id(), fixation);
        }
    }
    let planting_ids = unique(ids.plantings);
    if !planting_ids.is_empty() {
        for planting in ports.plantings.find(company_id, &planting_ids).await? {
            harvests.push(planting.harvest_id);
            labels.plantings.insert(planting.id, planting);
        }
    }
    let machine_ids = unique(ids.machines);
    if !machine_ids.is_empty() {
        labels.machines = ports
            .plantings
            .machines(company_id, &machine_ids)
            .await?
            .into_iter()
            .map(|machine| (machine.id, machine.name))
            .collect();
    }
    let purchase_request_ids = unique(ids.purchase_requests);
    if !purchase_request_ids.is_empty() {
        match ports
            .purchase_requests
            .find(company_id, &purchase_request_ids)
            .await
        {
            Ok(requests) => {
                labels.purchase_requests = requests
                    .into_iter()
                    .map(|request| (request.id, request.number))
                    .collect();
            }
            Err(error) => {
                tracing::warn!(%error, "the purchase requests' numbers could not be read");
            }
        }
    }
    let document_ids = unique(ids.documents);
    if !document_ids.is_empty() {
        for (id, summary) in ports.partners.summaries(company_id, &document_ids).await? {
            labels.partners.insert(id, summary.name);
            if let Some(document) = summary.document {
                labels.documents.insert(id, document);
            }
        }
    }
    let partner_ids: Vec<Uuid> = unique(partners)
        .into_iter()
        .filter(|id| !document_ids.contains(id))
        .collect();
    if !partner_ids.is_empty() {
        labels
            .partners
            .extend(ports.partners.names(company_id, &partner_ids).await?);
    }
    let product_ids = unique(products);
    if !product_ids.is_empty() {
        labels.products = ports
            .products
            .find(company_id, &product_ids)
            .await?
            .into_iter()
            .map(|product| (product.id, product))
            .collect();
    }
    let recorded_ids = unique(ids.recorded_products);
    if !recorded_ids.is_empty() {
        for recorded in ports
            .products
            .find_even_removed(company_id, &recorded_ids)
            .await?
        {
            if recorded.removed {
                labels.removed_products.insert(recorded.product.id);
            }
            labels
                .products
                .insert(recorded.product.id, recorded.product);
        }
    }
    let harvest_ids = unique(harvests);
    if !harvest_ids.is_empty() {
        labels.harvests = ports
            .harvests
            .find(company_id, &harvest_ids)
            .await?
            .into_iter()
            .map(|harvest| (harvest.id, harvest.name))
            .collect();
    }
    let account_ids = unique(ids.accounts);
    if !account_ids.is_empty() {
        labels.accounts = repositories
            .accounts
            .names(company_id, &account_ids)
            .await?;
    }
    let marked = unique(ids.transaction_cards);
    if !marked.is_empty() {
        labels.transaction_cards = repositories
            .cards
            .of_transactions(company_id, &marked)
            .await?;
    }
    let marked = unique(ids.settlement_cards);
    if !marked.is_empty() {
        labels.settlement_cards = repositories
            .cards
            .of_settlements(company_id, &marked)
            .await?;
        labels.both_sides = repositories
            .sharing
            .paid_on_both_sides(company_id, &marked)
            .await?;
        let on_credit: Vec<Uuid> = labels
            .settlement_cards
            .iter()
            .filter(|(_, card)| card.kind == CardKind::Credit)
            .map(|(id, _)| *id)
            .collect();
        if !on_credit.is_empty() {
            labels.settlement_bills = repositories
                .credit_cards
                .bills_of_settlements(company_id, &on_credit)
                .await?;
        }
    }
    let category_ids = unique(ids.categories);
    if !category_ids.is_empty() {
        labels.categories = repositories
            .categories
            .find_many(company_id, &category_ids)
            .await?
            .into_iter()
            .map(|category| (category.id(), category))
            .collect();
    }
    let ticket_ids = unique(ids.tickets);
    if !ticket_ids.is_empty() {
        labels.tickets = ports
            .tickets
            .find(company_id, &ticket_ids)
            .await?
            .into_iter()
            .map(|ticket| (ticket.id, ticket.scale_code))
            .collect();
    }
    let board_price_ids = unique(ids.board_prices);
    if !board_price_ids.is_empty() {
        labels.board_prices = repositories
            .board_prices
            .find_many(company_id, &board_price_ids)
            .await?
            .into_iter()
            .map(|entry| (entry.id(), entry))
            .collect();
    }
    titles.sort_by_key(|origin| origin.id());
    titles.dedup();
    if !titles.is_empty() {
        for title in repositories
            .titles
            .by_origins_with_history(company_id, &titles)
            .await?
        {
            let shown = !title.is_reversed()
                || matches!(
                    title.origin(),
                    TitleOrigin::Purchase(_) | TitleOrigin::Withdrawal(_)
                );
            if let Some(origin_id) = title.origin().id().filter(|_| shown) {
                labels.titles.insert(origin_id, title);
            }
        }
    }
    let allocation_ids = unique(
        ids.allocation_sales
            .into_iter()
            .chain(
                ids.origin_statuses
                    .iter()
                    .filter_map(|origin| match origin {
                        TitleOrigin::SaleAllocation(id) => Some(*id),
                        _ => None,
                    }),
            )
            .collect(),
    );
    if !allocation_ids.is_empty() {
        labels.allocation_sales = repositories
            .sales
            .sales_of_allocations(company_id, &allocation_ids)
            .await?;
    }
    let mut origins = ids.origin_statuses;
    origins.sort_by_key(|origin| origin.id());
    origins.dedup();
    if !origins.is_empty() {
        labels.origin_statuses = repositories
            .titles
            .origin_statuses(company_id, &origins)
            .await?;
    }
    let mut deliveries = ids.commissions;
    deliveries.sort_by_key(|origin| (origin.id(), origin.kind().as_str()));
    deliveries.dedup();
    if !deliveries.is_empty() {
        let mut found = repositories
            .commissions
            .of_deliveries(company_id, &deliveries)
            .await?;
        found.sort_by_key(|commission| {
            (
                commission.status().is_active(),
                commission.created_at(),
                commission.id(),
            )
        });
        for commission in found {
            if let Some(delivery_id) = commission.origin().id() {
                labels.commissions.insert(delivery_id, commission);
            }
        }
    }
    let offset_ids = unique(ids.offsets);
    if !offset_ids.is_empty() {
        for offset in repositories
            .settlements
            .offsets(company_id, &offset_ids)
            .await?
        {
            labels.offsets.insert(offset.id(), offset);
        }
        let by_other: Vec<Uuid> = labels
            .offsets
            .values()
            .filter(|offset| offset.purpose() == OffsetPurpose::PaidByOther)
            .map(Offset::id)
            .collect();
        if !by_other.is_empty() {
            labels.offset_labels = repositories
                .paid_by_other
                .labels_of(company_id, &by_other)
                .await?;
        }
    }
    let payment_ids = unique(ids.intercompany_payments);
    if !payment_ids.is_empty() {
        for view in repositories
            .sharing
            .intercompany_views_of(company_id, &payment_ids)
            .await?
        {
            labels.intercompany.insert(view.id, view);
        }
        labels.refunds_by_transaction = repositories
            .sharing
            .intercompany_refunds_of(company_id, &payment_ids)
            .await?
            .into_iter()
            .filter_map(|refund| Some((refund.account?.transaction_id, refund.id)))
            .collect();
    }
    let refund_ids = unique(ids.intercompany_refunds);
    if !refund_ids.is_empty() {
        labels.refund_payments = repositories
            .sharing
            .intercompany_refund_payments(company_id, &refund_ids)
            .await?;
    }
    let mut members = ids.members;
    members.extend(
        labels
            .offsets
            .values()
            .filter(|offset| offset.is_reversal())
            .filter_map(Offset::created_by),
    );
    let mut share_ids = ids.not_charged_amounts;
    share_ids.extend(ids.not_charged_titles.iter().copied());
    share_ids.extend(labels.titles.values().map(Title::id));
    let share_ids = unique(share_ids);
    if !share_ids.is_empty() {
        labels.undone_bills = repositories
            .titles
            .undone_bills(company_id, &share_ids)
            .await?;
        for share in repositories
            .settlements
            .not_charged_shares(company_id, &share_ids)
            .await?
        {
            let key = (share.title_id, share.installment_number);
            labels.not_charged_shares.insert(key, share.amount);
            labels.reversed_shares.insert(key, share.reversed);
            labels.encontro_shares.insert(key, share.encontro);
            if ids.advance_shares {
                labels.advance_shares.insert(key, share.advance);
            }
        }
    }
    if !ids.guides.is_empty() {
        labels.guides = repositories
            .purchase_withholdings
            .guides(company_id, &GuideFilter::named(ids.guides))
            .await?
            .into_iter()
            .map(|guide| (guide.title_id, guide))
            .collect();
    }
    let not_charged_ids = unique(ids.not_charged_titles);
    if !not_charged_ids.is_empty() {
        for entry in repositories
            .settlements
            .not_charged_of_titles(company_id, &not_charged_ids)
            .await?
        {
            members.extend(entry.offset.created_by());
            members.extend(entry.offset.reversed_by());
            let mut by_title: HashMap<Uuid, Vec<Settlement>> = HashMap::new();
            for settlement in &entry.settlements {
                by_title
                    .entry(settlement.title_id())
                    .or_default()
                    .push(settlement.clone());
            }
            for (title_id, settlements) in by_title {
                labels
                    .not_charged
                    .entry(title_id)
                    .or_default()
                    .push(NotChargedOfTitles {
                        offset: entry.offset.clone(),
                        settlements,
                        commission_reversed: entry.commission_reversed,
                    });
            }
        }
    }
    let member_ids = unique(members);
    if !member_ids.is_empty() {
        labels.members = ports.members.names(company_id, &member_ids).await?;
    }
    Ok(labels)
}
