//! "Não cobrar" on one title of one company (#140 N1, ADR 0042 amendment A2, A11, A12): the
//! owner's choice, item by item, with a reason, closing a receivable (`not_charged`) or a payable
//! (`creditor_forgave`) with no account and no transaction; undone by a reversal with a reason.
pub mod commission;
#[cfg(test)]
mod commission_tests;
pub mod origin_guard;
#[cfg(test)]
mod origin_guard_tests;
pub mod preview;
pub mod register;
#[cfg(test)]
mod reports_tests;
pub mod reverse;
#[cfg(test)]
mod tests;
pub mod token;

use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::usecases::brokerage::bill_months;
use crate::application::usecases::period_lock::{check_month, refuse_closed};
use crate::application::usecases::reversal::{BILL_UNDONE, owes_nothing_more};
use crate::application::usecases::{Repositories, invalid, rule};
use crate::enterprise::entities::offset::{NotChargedDraft, Offset, PlannedOffset};
use crate::enterprise::entities::title::{Title, title_has_reimbursement};
use crate::enterprise::value_objects::calendar::{AFTER_TODAY, date_of, today};
use crate::enterprise::value_objects::commission_origin::CommissionOrigin;
use crate::enterprise::value_objects::commission_status::CommissionStatus;
use crate::enterprise::value_objects::not_charged_reason::NotChargedReason;
use crate::enterprise::value_objects::reversal_cause::ReversalCause;
use crate::enterprise::value_objects::reversal_reason::ReversalReason;
use crate::enterprise::value_objects::title_origin::TitleOrigin;
use commission::{ConfirmedDebit, TitleCommission, commission_of};
use token::{PreviewClaims, SESSION_CHANNEL, TitleBinding};

pub const READ_PERMISSION: &str = "title:read";
pub const OWNER_ONLY: &str = "Só o dono da companhia pode Não cobrar.";
pub const CONFIRM_ON_SCREEN: &str = "Para Não cobrar, confirme na tela da conta.";
pub const ORIGIN_EXCLUDED: &str =
    "Esta conta não pode deixar de ser cobrada (folha de pagamento ou guia de impostos).";
pub const TITLE_INTERCOMPANY: &str =
    "Contas de acerto entre companhias só deixam de ser cobradas pelas duas companhias juntas.";
pub const COMMISSION_PENDING: &str =
    "Esta conta tem comissão de corretor e, por enquanto, não pode deixar de ser cobrada.";
pub const PREVIEW_STALE: &str =
    "A conta mudou depois da prévia. Confira de novo antes de confirmar.";
pub const BEFORE_ISSUE: &str = "A data não pode ser antes da emissão da conta.";

pub fn owner_only() -> UseCaseError {
    UseCaseError::ForbiddenBecause {
        permission: "owner",
        message: OWNER_ONLY.to_string(),
    }
}

pub fn confirm_on_screen() -> UseCaseError {
    UseCaseError::ForbiddenBecause {
        permission: "owner",
        message: CONFIRM_ON_SCREEN.to_string(),
    }
}

pub fn preview_stale() -> UseCaseError {
    UseCaseError::Conflict {
        code: "preview_stale",
        message: PREVIEW_STALE.to_string(),
    }
}

/// A2.2 step 1: a user (an integration key gets 403) who owns the active company now.
pub fn require_owner(actor: &Actor) -> Result<Uuid, UseCaseError> {
    let user_id = actor.caller().require_user()?;
    if !actor.is_owner() {
        return Err(owner_only());
    }
    Ok(user_id)
}

/// The writes refuse an assistant connection outright (A12.4): only the owner applies, on screen.
pub fn require_owner_on_screen(actor: &Actor) -> Result<Uuid, UseCaseError> {
    let user_id = require_owner(actor)?;
    if actor.caller().assistant_connection_id().is_some() {
        return Err(confirm_on_screen());
    }
    Ok(user_id)
}

pub struct NotChargedInput {
    pub title_id: Uuid,
    pub amount: i64,
    pub settled_on: NaiveDate,
    pub reason: String,
    pub version: i64,
    /// "Estornar a comissão também?": the commission of a sale's bill, taken back whole.
    pub reverse_commission: bool,
}

pub struct Checked {
    pub title: Title,
    pub reason: NotChargedReason,
    pub planned: PlannedOffset,
    pub after: Title,
    pub commission: TitleCommission,
}

pub fn issued_on(title: &Title) -> NaiveDate {
    date_of(title.created_at())
}

fn live(status: CommissionStatus) -> bool {
    matches!(status, CommissionStatus::Pending | CommissionStatus::Earned)
}

/// A12.7 (CR 2): a purchase payable whose delivery has a live commission, and a fixation receivable
/// whose contract has one, wait for a later design. A sale's bill asks what to do with its own.
async fn has_undecided_commission(
    repositories: &Repositories,
    company_id: Uuid,
    title: &Title,
) -> Result<bool, UseCaseError> {
    if let TitleOrigin::Purchase(id) = title.origin() {
        return Ok(repositories
            .commissions
            .of_deliveries(company_id, &[CommissionOrigin::Purchase(id)])
            .await?
            .iter()
            .any(|commission| live(commission.status())));
    }
    let TitleOrigin::Fixation(fixation_id) = title.origin() else {
        return Ok(false);
    };
    let Some(fixation) = repositories.fixations.find(company_id, fixation_id).await? else {
        return Ok(false);
    };
    let brokerage_ids: Vec<Uuid> = repositories
        .brokerages
        .of_contract(company_id, fixation.contract_id())
        .await?
        .iter()
        .map(|brokerage| brokerage.id())
        .collect();
    if brokerage_ids.is_empty() {
        return Ok(false);
    }
    Ok(repositories
        .commissions
        .of_brokerages(company_id, &brokerage_ids)
        .await?
        .iter()
        .any(|commission| live(commission.status())))
}

/// A11.10 `can_not_charge`: whether the actor, an owner as a user, may "Não cobrar" the title now
/// (open, not inter-company, of an allowed origin and category). The screen hides the action
/// otherwise; the register still checks everything.
pub async fn can_not_charge(
    repositories: &Repositories,
    actor: &Actor,
    title: &Title,
) -> Result<bool, UseCaseError> {
    if require_owner_on_screen(actor).is_err() || title.open_amount() <= 0 {
        return Ok(false);
    }
    Ok(excluded(repositories, actor.company_id(), title)
        .await?
        .is_none())
}

/// A2.1 and A12.7: the refusal of a title "Não cobrar" never closes (inter-company, payroll, a
/// withheld tax by origin or by its system category, user 2026-12-16; a live commission of a
/// purchase or fixation), or `None`.
async fn excluded(
    repositories: &Repositories,
    company_id: Uuid,
    title: &Title,
) -> Result<Option<UseCaseError>, UseCaseError> {
    if title.origin().is_intercompany() {
        return Ok(Some(rule("offset_title_intercompany", TITLE_INTERCOMPANY)));
    }
    if title.is_reimbursed() {
        return Ok(Some(title_has_reimbursement().into()));
    }
    if owes_nothing_more(repositories, title).await? {
        return Ok(Some(rule("not_charged_origin_excluded", BILL_UNDONE)));
    }
    let category = repositories
        .categories
        .find(company_id, title.category_id())
        .await?;
    let payroll_or_tax = category.is_some_and(|category| {
        category.is_payroll()
            || category.system_key()
                == Some(
                    crate::enterprise::value_objects::system_category::SystemCategory::WithheldTax,
                )
    });
    if payroll_or_tax
        || matches!(
            title.origin(),
            TitleOrigin::EmployeePayment(_) | TitleOrigin::MonthlyWithholding(_)
        )
    {
        return Ok(Some(rule("not_charged_origin_excluded", ORIGIN_EXCLUDED)));
    }
    if has_undecided_commission(repositories, company_id, title).await? {
        return Ok(Some(rule(
            "not_charged_commission_pending",
            COMMISSION_PENDING,
        )));
    }
    Ok(None)
}

/// A2.2's checks in order, every one before any write; plans the offset on a copy of the title.
pub async fn check(
    repositories: &Repositories,
    actor: &Actor,
    user_id: Uuid,
    input: &NotChargedInput,
) -> Result<Checked, UseCaseError> {
    let company_id = actor.company_id();
    let reason = NotChargedReason::parse(&input.reason)?;
    if input.settled_on > today() {
        return Err(invalid("settled_on", AFTER_TODAY));
    }
    if input.amount <= 0 {
        return Err(invalid("amount", "Informe um valor maior que zero."));
    }
    capped_money("amount", input.amount)?;

    let title = repositories
        .titles
        .find(company_id, input.title_id)
        .await?
        .ok_or(UseCaseError::NotFound("title"))?;
    if let Some(refusal) = excluded(repositories, company_id, &title).await? {
        return Err(refusal);
    }
    if input.settled_on < issued_on(&title) {
        return Err(invalid("settled_on", BEFORE_ISSUE));
    }
    if title.version() != input.version {
        return Err(UseCaseError::Repository(
            shared_kernel::RepositoryError::Conflict("finance.titles".to_string()),
        ));
    }
    let mut after = title.clone();
    let planned = Offset::not_charge(
        NotChargedDraft {
            company_id,
            amount: input.amount,
            settled_on: input.settled_on,
            reason: reason.clone(),
            created_by: user_id,
        },
        &mut after,
    )?;
    check_month(repositories, company_id, input.settled_on).await?;
    let cause = input.reverse_commission.then_some(ReversalCause {
        reason: ReversalReason::NotCharged,
        settled_on: input.settled_on,
        month_closed: false,
        created_by: Some(user_id),
        offset_id: Some(planned.offset.id()),
    });
    let commission = commission_of(repositories, company_id, &title, cause).await?;
    refuse_closed(repositories, &bill_months(&commission.books)).await?;
    Ok(Checked {
        title,
        reason,
        planned,
        after,
        commission,
    })
}

pub fn claims(
    actor: &Actor,
    user_id: Uuid,
    checked: &Checked,
    input: &NotChargedInput,
    confirmed: &[ConfirmedDebit<'_>],
) -> PreviewClaims {
    PreviewClaims {
        company_id: actor.company_id(),
        actor_id: user_id,
        channel: SESSION_CHANNEL,
        titles: vec![TitleBinding {
            id: checked.title.id(),
            version: checked.title.version(),
            open_amount: checked.title.open_amount(),
        }],
        amount: input.amount,
        settled_on: input.settled_on,
        reason: checked.reason.as_str().to_string(),
        reverse_commission: input.reverse_commission,
        commissions: checked.commission.bindings.clone(),
        broker_payables: checked.commission.payable_bindings.clone(),
        charged_brokers: confirmed
            .iter()
            .map(|(_, proposal)| proposal.broker_id())
            .collect(),
    }
}

pub fn title_summary(title: &Title) -> serde_json::Value {
    json!({
        "id": title.id(),
        "kind": title.kind().as_str(),
        "origin": title.origin().kind().as_str(),
        "description": title.description(),
        "amount": title.amount(),
    })
}

pub fn offset_summary(offset: &Offset) -> serde_json::Value {
    json!({
        "id": offset.id(),
        "purpose": offset.purpose().as_str(),
        "amount": offset.amount(),
        "settled_on": offset.settled_on(),
        "created_by": offset.created_by(),
        "created_at": offset.created_at(),
    })
}
