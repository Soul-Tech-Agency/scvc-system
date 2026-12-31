pub mod from_fiscal_note;
pub mod get;
pub mod list;
pub mod payables;
pub mod purge;
pub mod register;
pub mod remove;
pub mod repeated;
pub mod update;

use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, DomainError, RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::usecases::document::PAYROLL_LINE;
use crate::application::usecases::intercompany::hidden_payroll;
use crate::application::usecases::{LabelIds, Repositories};
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::entities::title::{InstallmentDraft, Title};
use crate::enterprise::value_objects::title_origin::TitleOrigin;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InstallmentInput {
    pub due_on: NaiveDate,
    pub amount: i64,
}

impl InstallmentInput {
    pub fn draft(&self) -> InstallmentDraft {
        InstallmentDraft {
            due_on: self.due_on,
            amount: self.amount,
        }
    }
}

pub fn drafts(installments: &[InstallmentInput]) -> Vec<InstallmentDraft> {
    installments.iter().map(InstallmentInput::draft).collect()
}

pub fn capped_installments(installments: &[InstallmentInput]) -> Result<(), DomainError> {
    installments
        .iter()
        .try_for_each(|installment| capped_money("installments", installment.amount).map(drop))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TitleView {
    pub title: Title,
    pub settlements: Vec<Settlement>,
}

/// The bills of a payroll payment between companies as who can't see the payroll reads them. Only
/// for what is answered, never for a bill that will be saved.
async fn hide_payroll(
    repositories: &Repositories,
    actor: &Actor,
    titles: Vec<&mut Title>,
) -> Result<(), UseCaseError> {
    let ids: Vec<Uuid> = titles
        .iter()
        .filter(|title| title.origin().is_intercompany())
        .map(|title| title.id())
        .collect();
    let hidden = hidden_payroll(repositories.sharing.as_ref(), actor, &ids).await?;
    for title in titles {
        if hidden.contains(&title.id()) {
            title.describe(PAYROLL_LINE)?;
        }
    }
    Ok(())
}

pub fn check_version(title: &Title, version: Option<i64>) -> Result<(), UseCaseError> {
    match version {
        Some(version) if version != title.version() => Err(UseCaseError::Repository(
            RepositoryError::Conflict("finance.titles".to_string()),
        )),
        _ => Ok(()),
    }
}

pub fn title_json(title: &Title) -> serde_json::Value {
    json!({
        "id": title.id(),
        "company_id": title.company_id(),
        "kind": title.kind().as_str(),
        "partner_id": title.partner_id(),
        "description": title.description(),
        "category_id": title.category_id(),
        "origin": title.origin().kind().as_str(),
        "origin_id": title.origin().id(),
        "planting_id": title.planting_id(),
        "machine_id": title.machine_id(),
        "purchase_request_id": title.purchase_request_id(),
        "installments": title
            .installments()
            .iter()
            .map(|installment| json!({
                "number": installment.number(),
                "due_on": installment.due_on(),
                "amount": installment.amount(),
                "settled": installment.settled(),
            }))
            .collect::<Vec<_>>(),
        "created_at": title.created_at(),
        "deleted_at": title.deleted_at(),
    })
}

pub fn label_ids<'a>(
    titles: impl Iterator<Item = &'a Title>,
    settlements: &[Settlement],
) -> LabelIds {
    let mut ids = LabelIds::default();
    for title in titles {
        ids.partners.extend(title.partner_id());
        ids.partners.extend(
            title
                .installments()
                .iter()
                .filter_map(|installment| Some(installment.reimbursement()?.partner_id)),
        );
        ids.categories.push(title.category_id());
        ids.plantings.extend(title.planting_id());
        ids.machines.extend(title.machine_id());
        ids.purchase_requests.extend(title.purchase_request_id());
        if title.is_generated() {
            ids.origin_statuses.push(title.origin());
        }
        ids.intercompany_payments
            .extend(title.origin().intercompany_payment_id());
        ids.intercompany_refunds
            .extend(title.origin().intercompany_refund_id());
        ids.not_charged_amounts.push(title.id());
        if matches!(title.origin(), TitleOrigin::MonthlyWithholding(_)) {
            ids.guides.push(title.id());
        }
    }
    ids.intercompany_payments.extend(
        settlements
            .iter()
            .filter_map(Settlement::intercompany_payment_id),
    );
    ids.accounts
        .extend(settlements.iter().filter_map(Settlement::account_id));
    ids.settlement_cards.extend(
        settlements
            .iter()
            .filter(|settlement| settlement.account_id().is_some())
            .map(Settlement::id),
    );
    ids.offsets
        .extend(settlements.iter().filter_map(Settlement::offset_id));
    ids
}

/// #140 A2.6: also load the title's "Não cobrar" history (reasons and authors), for a caller who
/// reads the title.
pub fn with_not_charged_history(mut ids: LabelIds, title: &Title) -> LabelIds {
    ids.not_charged_titles.push(title.id());
    ids
}
